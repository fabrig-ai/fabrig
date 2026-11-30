//! The application's settings, passed after parsing (protocol/configuration.md, 1, and protocol/configuration-engine.md, 1).
use crate::{Engine, Policy, Problems, domain};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::authority;
use skein_lib::List;

/// Give an engine parsed with `Defaults::Passed` the application's defaults, then check
/// its seed projects against them. The core checks the defaults themselves at each start.
/// # Errors
/// The document's problems against the defaults, at the document's paths.
pub fn pass(engine: &mut Engine, defaults: jig_domain_core_vocabulary::settings::Defaults) -> Result<(), Problems> {
    assert!(engine.defaults != crate::Defaults::Document, "pass requires passed defaults");
    if engine.defaults == crate::Defaults::PassedProviders {
        engine.provider_defaults = Some(defaults.providers);
    }
    engine.llm.models = defaults.models;
    engine.charters = defaults.charters;
    engine.templates = defaults.templates;
    engine.rules = defaults.rules;
    engine.brought = defaults.brought;
    let mut policies = List::with_capacity(defaults.policies.len());
    for (number, policy) in &defaults.policies {
        policies
            .push(Policy {
                name: policy.name.clone(),
                number: *number,
                policy: policy.policy.clone(),
                roles: policy.permissions.clone(),
                templates: policy.templates.clone(),
            })
            .expect("one entry per passed policy");
    }
    engine.policies = policies.into_boxed();
    let mut problems = Problems::empty();
    crate::projects::resolve(engine, &mut problems);
    if problems.is_empty() {
        domain::seeds(engine, &mut problems);
    }
    if problems.is_empty() {
        domain::check_needs(engine, &mut problems);
    }
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

pub(crate) fn document(engine: &mut Engine, problems: &mut Problems) {
    if engine.defaults == crate::Defaults::Document {
        crate::projects::resolve(engine, problems);
        if problems.is_empty() {
            domain::seeds(engine, problems);
        }
        domain::document_defaults(engine, problems);
        if problems.is_empty() {
            domain::check_needs(engine, problems);
        }
    }
}

pub(crate) fn empty_rules() -> authority::Rules {
    authority::Rules {
        ceiling: authority::Authority {
            tools: authority::Tools(0),
            models: authority::Models::NONE,
            grants: Box::default(),
            delegation: authority::Delegation { kinds: Box::default(), tasks: 0, depth: 0 },
            budget: authority::Budget { spend: 0, deadline: None },
            notes: authority::Scopes(0),
            note_resources: Box::default(),
        },
        period_spend: 0,
        minimum_run_spend: 0,
        maximum_run_spend: 0,
        implies: authority::Implies::new(Box::default(), 0).expect("empty implications"),
        requirements: Box::default(),
    }
}

pub(crate) struct Offers {
    pub charters: Option<Box<[jig_domain_core_vocabulary::Charter]>>,
    pub templates: Option<Box<[jig_domain_core_vocabulary::Template]>>,
}
pub(crate) fn offers(
    document: &skein_json::Document,
    object: &mut crate::read::Object,
    llm: Option<&crate::Llm>,
    limits: &crate::Limits,
    directories: &crate::Directories,
    defaults: crate::Defaults,
    problems: &mut Problems,
) -> Offers {
    let path = crate::Path::root();
    if defaults != crate::Defaults::Document {
        for name in [b"charters".as_slice(), b"templates", b"policies", b"rules"] {
            if object.member(document, name).is_some() {
                problems.push(path.member(name), crate::What::Stored);
            }
        }
        return Offers { charters: Some(Box::default()), templates: Some(Box::default()) };
    }
    let mut charters = None;
    if let Some(at) = object.required(document, b"charters", &path, problems)
        && let Some(llm) = llm
    {
        charters = crate::charters::parse(document, at, &path.member(b"charters"), llm, limits, directories, problems);
    }
    let configured = match llm {
        Some(llm) => llm.models(),
        None => Box::default(),
    };
    let mut templates = None;
    if let Some(at) = object.required(document, b"templates", &path, problems) {
        templates = crate::templates::templates(
            document,
            at,
            &path.member(b"templates"),
            charters.as_deref().unwrap_or(&[]),
            &configured,
            limits,
            problems,
        );
    }
    Offers { charters, templates }
}

/// Pass all defaults, with the providers used at this start and the application's constants.
/// # Errors
/// Seed project or default reference problems, at their document paths.
pub fn pass_providers(
    engine: &mut Engine,
    defaults: jig_domain_core_vocabulary::settings::Defaults,
    running: &[crate::llm::ProviderSetting],
    fixed: Box<[crate::llm::ProviderSetting]>,
) -> Result<(), Problems> {
    assert_eq!(engine.defaults, crate::Defaults::PassedProviders, "provider defaults mode");
    let mut providers = List::with_capacity(crate::llm::PROVIDERS);
    let mut endpoints = List::with_capacity(crate::llm::ENDPOINTS);
    for value in running.iter().chain(fixed.iter()) {
        providers.push(value.provider.clone()).expect("application providers bounded");
        for endpoint in &value.endpoints {
            endpoints.push(endpoint.clone()).expect("application endpoints bounded");
        }
    }
    engine.llm.providers = providers.into_boxed();
    engine.llm.endpoints = endpoints.into_boxed();
    engine.fixed_llm_providers = fixed;
    pass(engine, defaults)
}
