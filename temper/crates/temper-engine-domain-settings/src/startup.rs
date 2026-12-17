//! Prepare the engine root's typed configuration and check its startup bounds
//! (temper/docs/design/domain/root-translation.md, 1).
use alloc::boxed::Box;
use jig_domain_contract::StartProblem;
use jig_domain_core::{
    Engine,
    engine::{Peer, application},
    settings::{CatalogueModel, catalogue},
};
use jig_domain_core_vocabulary::{authority, people, tasks};
use jig_domain_link::JobBound;
use skein_lib::{Duration, Env, List, Queue, Time, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::{Limits, core_limits, environment_core, run_policy_bound, valid};
use temper_engine_domain_room as room;
use temper_engine_domain_translate::{
    self as translate,
    configuration::{Config, forge_declaration},
    landing_policy as policy_translate,
};

/// What the root keeps of its configuration once its children hold theirs.
#[derive(Hash, Debug)]
pub struct RootConfig {
    pub prepare_kind: Option<JobBound>,
    pub merge_kind: Option<JobBound>,
    pub close_kind: Option<JobBound>,
    pub finish_kind: Option<JobBound>,
    pub land_kind: Option<JobBound>,
    pub trial_kind: Option<JobBound>,
    pub warm_kind: Option<JobBound>,
    pub head_kind: Option<JobBound>,
    pub write_kind: Option<JobBound>,
    pub publish_kind: Option<JobBound>,
    pub forge_connector: u16,
    pub deployment_id: [u8; 16],
    pub tool_families: jig_domain_contract::settings::ToolFamilies,
}

/// The two configured children and the settings the root keeps beside them.
#[derive(Debug)]
pub struct Prepared {
    pub engine: Engine,
    pub forge: forge::Domain,
    pub root_config: RootConfig,
    pub host_part: room::HostPart,
    pub period_span: Duration,
    pub playground_policy: Option<u32>,
    pub playground_endpoint: Option<u32>,
    pub kinds_stock: Option<Box<[forge::settings::Stock]>>,
    pub model_catalogue: Box<[CatalogueModel]>,
    pub models: Box<[jig_domain_core::Model]>,
    pub status: Status,
    pub connectors: u32,
    pub work_settings: crate::work::WorkSettings,
}

#[expect(
    clippy::too_many_lines,
    clippy::manual_map,
    reason = "the two children's settings are prepared in startup order, without closures"
)]
pub fn prepare(mut config: Config, limits: &Limits) -> Result<Prepared, StartProblem> {
    assert!(valid(limits), "root limits are valid");
    assert!(
        config.core.settings.deployment_provider != 0,
        "deployment service provider differs from forge sign-in provider 0"
    );
    assert!(config.core.connectors.len() == 1, "the forge is the deployment's one connector");
    let forge_connector = *config.core.connectors.first().expect("one connector");
    for charter in &config.core.defaults.charters {
        assert!(
            match run_policy_bound(&charter.policy, limits) {
                Some(bytes) => bytes <= u64::from(limits.journal.run_bytes),
                None => false,
            },
            "each charter's run policy fits the assignment bound: charter {} needs {:?}, bound {}",
            charter.number,
            run_policy_bound(&charter.policy, limits),
            limits.journal.run_bytes
        );
    }
    assert!(
        config.core.settings.resume_bytes > 0 && config.core.settings.resume_bytes <= limits.journal.transcript_bytes,
        "configured task transcript bound fits the root's owned-byte limit"
    );
    assert!(
        limits.forge.judge_projects >= limits.authority.projects
            && limits.forge.judge_criteria >= limits.authority.requirements,
        "forge judge table covers authority policy bounds"
    );
    assert!(
        config.core.seed_projects.len() <= usize::try_from(limits.authority.projects).expect("project bound"),
        "permission policy project bound"
    );
    for project in &config.core.seed_projects {
        let mappings = &project.policy.permissions;
        let count = skein_lib::len_u64(mappings.len());
        let unit = u64::try_from(size_of::<people::PermissionRole>()).expect("type size fits u64");
        assert!(
            match count.checked_mul(unit) {
                Some(bytes) => bytes <= u64::from(limits.journal.transcript_bytes),
                None => false,
            },
            "permission policy bound"
        );
    }
    for owner in &config.core.owners {
        if owner.project == people::DEPLOYMENT {
            continue;
        }
        assert!(
            seed_policy(&config.core.seed_projects, owner.project).is_some(),
            "bootstrap owner names configured policy"
        );
        assert!(
            match seed_policy(&config.core.seed_projects, owner.project).expect("known policy").escalation_role {
                Some(role) => role <= 3,
                None => false,
            },
            "current root requires final escalation role"
        );
    }
    let mut forge_config = core::mem::replace(
        &mut config.forge,
        temper_engine_domain_forge::Config { push: None, namespace: Box::new([]), writers: Box::new([]) },
    );
    forge_config.namespace = Box::from(config.core.deployment);
    let mut forge = forge::Domain::new(
        &forge_limits(limits),
        config.core.seed,
        forge_config,
        &config.identities,
        &config.forges,
        config.under_box,
    )
    .expect("valid forge configuration");
    if let Some(machine) = config.machine.take() {
        forge.set_machine(machine);
    }
    let playground_policy = match config.core.defaults.policies.first() {
        Some((number, _)) => Some(*number),
        None => None,
    };
    let playground_endpoint = match &config.playground {
        Some(configured) => playground_endpoint(&config.core.settings, configured.provider),
        None => None,
    };
    forge.configure_playground(config.playground.take());
    assert!(
        add_configured_requirements(
            &mut config.core.defaults.rules,
            &policy_translate::standing_requirements(forge_connector),
            &limits.authority,
        ),
        "standing landing requirements fit authority configuration"
    );
    forge.hold_landings(config.landing_held);
    let mut declares_forge_kinds = false;
    for kind in &config.core.kinds {
        declares_forge_kinds |= kind.connector == forge_connector;
    }
    let stock = config.kinds_stock;
    let kinds_stock = if declares_forge_kinds {
        Some(stock)
    } else {
        forge.give_settings_defaults(stock);
        None
    };
    let mut prepare_kind = None;
    let mut merge_kind = None;
    let mut close_kind = None;
    let mut head_kind = None;
    let mut write_kind = None;
    let mut publish_kind = None;
    let mut finish_kind = None;
    let mut land_kind = None;
    let mut trial_kind = None;
    let mut warm_kind = None;
    for bound in &config.core.jobs {
        if bound.kind.0 == forge::PREPARE_KIND {
            prepare_kind = Some(*bound);
        }
        if bound.kind.0 == forge::CLOSE_KIND {
            close_kind = Some(JobBound { result: temper_protocol_worker_wire::CLOSE_RESULT_BYTES, ..*bound });
        }
        if bound.kind.0 == forge::TRIAL_KIND {
            trial_kind = Some(*bound);
        }
        if bound.kind.0 == forge::WARM_KIND {
            warm_kind = Some(*bound);
        }
        if bound.kind.0 == forge::LAND_KIND {
            land_kind = Some(*bound);
        }
        if bound.kind.0 == forge::FINISH_KIND {
            finish_kind = Some(*bound);
        }
        if bound.kind.0 == forge::HEAD_KIND {
            head_kind = Some(*bound);
        }
        if bound.kind.0 == forge::PUBLISH_WAYS_KIND {
            publish_kind = Some(*bound);
        }
        if bound.kind.0 == forge::WRITE_KIND {
            write_kind = Some(*bound);
        }
        if bound.kind.0 == forge::MERGE_KIND {
            merge_kind = Some(*bound);
        }
    }
    if let Some(bound) = merge_kind {
        forge.merge_kind(bound.spec, bound.result);
    }
    if let Some(bound) = close_kind {
        forge.close_kind(bound.spec, bound.result);
    }
    let prepare_capacity = (limits.tasks.spec_bytes, limits.tasks.result_bytes);
    let turn_capacity = turn_capacity(limits);
    forge.give_repair_spec_bytes(limits.tasks.spec_bytes);
    forge.give_file_turn_refusal(translate::project_settings::turn_refusal(
        prepare_kind.is_some(),
        prepare_capacity,
        turn_capacity,
    ));
    let root_config = RootConfig {
        prepare_kind,
        merge_kind,
        close_kind,
        finish_kind,
        land_kind,
        trial_kind,
        warm_kind,
        head_kind,
        write_kind,
        publish_kind,
        forge_connector,
        deployment_id: config.core.deployment,
        tool_families: config.core.settings.tools,
    };
    config.core.kept_starts = Box::new([
        tasks::KeptStart { connector: forge_connector, code: translate::CHANGE_CODE },
        tasks::KeptStart { connector: forge_connector, code: translate::GOAL_CLOSER_CODE },
    ]);
    let chat = room::COPY_CHAT_CHARTER;
    for charter in &config.core.defaults.charters {
        if charter.number == chat && charter.name.as_deref() == Some(b"chat") {
            config.core.charter_capabilities =
                Some(jig_domain_core::settings::CharterCapabilities { target: chat, source: 2 });
            break;
        }
    }
    let declarations = [forge_declaration(forge_connector, limits.forge.tasks)];
    // temper/docs/design/domain/agent/agents.md, 2: the person answers in their inbox.
    config.core.person_answers = true;
    config.core.answering_charters = Box::new([chat]);
    config.core.budgets = jig_domain_core::settings::Budgets::Off;
    config.core.charter_admission = Some(room::engine_terms(&config.host_part));
    let model_catalogue = if config.core.defaults.models.is_empty() {
        catalogue::defaults(&config.core.settings)
    } else {
        ordered_catalogue(&config.core.defaults.models)
    };
    let models = catalogue::rows(&model_catalogue);
    let connectors = u32::try_from(config.core.connectors.len()).expect("bounded connectors");
    let work_settings = crate::work::WorkSettings::new(&config.core.defaults);
    let configured = jig_domain_core_vocabulary::settings::preview::PreviewValues::configured_charters(
        &config.core.defaults.charters,
        &model_catalogue,
        config.core.charter_capabilities,
    );
    let mut engine = Engine::new(config.core, &declarations, &core_limits(limits))?;
    let status = status(&mut engine, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits });
    forge.give_deployment_charters(crate::charter_room::snapshot_preview(
        configured.preview(),
        forge.charters().review,
        &core_limits(limits),
        &config.host_part,
        &[],
    ));
    Ok(Prepared {
        engine,
        forge,
        root_config,
        host_part: config.host_part,
        period_span: config.period_span,
        playground_policy,
        playground_endpoint,
        kinds_stock,
        model_catalogue,
        models,
        status,
        connectors,
        work_settings,
    })
}

/// Last answer to the root's read-only application exchange.
#[derive(Hash, Debug)]
pub struct Status {
    pub deployment: temper_engine_domain_store::Deployment,
    pub transcript_bytes: u64,
    pub header_pending: bool,
}

pub fn status(engine: &mut Engine, env: &Env<Limits>) -> Status {
    // This exchange is synchronous and owns no request number outside this call.
    const REQUEST: Token = Token::new(0);
    let mut out = Queue::uncapped();
    jig_domain_core::step(
        engine,
        &environment_core(env),
        jig_domain_core::Event::Application(application::In::Status { request: REQUEST }),
        &mut out,
    );
    let Some(jig_domain_core::Request::Now(Peer::Application(application::Out::Status {
        request: REQUEST,
        deployment,
        transcript_bytes,
        header_pending,
    }))) = out.pop()
    else {
        unreachable!("status answers its request immediately");
    };
    assert!(out.is_empty(), "status advances no work");
    Status { deployment: *deployment, transcript_bytes, header_pending }
}

fn ordered_catalogue(given: &[CatalogueModel]) -> Box<[CatalogueModel]> {
    let mut rows = List::with_capacity(tasks::MODELS);
    for number in 1..=tasks::MODELS {
        for row in given {
            if row.number == number {
                rows.push(row.clone()).expect("catalogue bound");
                break;
            }
        }
    }
    rows.into_boxed()
}

#[must_use]
pub const fn forge_limits(limits: &Limits) -> forge::Limits {
    forge::Limits {
        waits: limits.waits,
        authority_segments: limits.authority.segments,
        authority_segment_bytes: limits.authority.segment_bytes,
        rerun_processes: limits.rerun_processes,
        ..limits.forge
    }
}

/// Configuration `Domain::new` asserts against (or, for `Workers`, returns),
/// refused at start before the root is made (domain/root-translation.md, 1), each naming
/// the part that breaks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Configured worker membership exceeds its priced count or name bound.
    Workers(StartProblem),
    /// The charter at this index: its run policy's bytes, `None` past `u64`,
    /// beyond `journal.run_bytes`.
    Run { charter: usize, bytes: Option<u64> },
    /// The configured `core.resume_bytes` is 0 or beyond `journal.transcript_bytes`.
    Resume { bytes: u32 },
    /// The forge's judges hold fewer projects than the authority's policies.
    JudgeProjects,
    /// The forge's judges hold fewer criteria than the authority's requirements.
    JudgeCriteria,
    /// A seeded owner's project names no escalation role from 0 to 3.
    Escalation { project: u32 },
    /// The deployment's landing rules (`None`) or a project's: beyond
    /// document bridge's byte, rule or gate bounds.
    Landing { project: Option<u32> },
    /// A project's permission mappings, `None` past `u64`, beyond
    /// `journal.transcript_bytes`.
    Permissions { project: u32, bytes: Option<u64> },
    /// The full seed policy, `None` past
    /// accounting bounds, beyond `policy_bytes`.
    Policy { project: u32, bytes: Option<u64> },
    /// The forges' writers or git identities beyond the forge's repositories,
    /// or the namespace and writers beyond the forge client's `op_bytes`.
    Forges,
}

/// Hold the configuration to the root's limits as `Domain::new` does, and
/// return each part it would assert on; empty, the root can be made.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one pass mirrors the root's construction step by step")]
pub fn refused(mut config: Config, limits: &Limits) -> Box<[Refused]> {
    let room = u32::try_from(config.core.defaults.charters.len().saturating_add(config.core.owners.len()))
        .expect("bounded configuration")
        .saturating_add(u32::try_from(config.core.seed_projects.len()).expect("bounded projects").saturating_mul(2))
        .saturating_add(7);
    let mut refused = List::with_capacity(room);
    if let Err(problem) = jig_domain_core::worker_membership(&config.core.defaults.workers, &core_limits(limits)) {
        refused.push(Refused::Workers(StartProblem::Membership(problem))).expect("counted refusals");
    }
    for (charter, configured) in config.core.defaults.charters.iter().enumerate() {
        let bytes = run_policy_bound(&configured.policy, limits);
        let fits = match bytes {
            Some(bytes) => bytes <= u64::from(limits.journal.run_bytes),
            None => false,
        };
        if !fits {
            refused.push(Refused::Run { charter, bytes }).expect("counted refusals");
        }
    }
    let resume = config.core.settings.resume_bytes;
    if resume == 0 || resume > limits.journal.transcript_bytes {
        refused.push(Refused::Resume { bytes: resume }).expect("counted refusals");
    }
    if limits.forge.judge_projects < limits.authority.projects {
        refused.push(Refused::JudgeProjects).expect("counted refusals");
    }
    if limits.forge.judge_criteria < limits.authority.requirements {
        refused.push(Refused::JudgeCriteria).expect("counted refusals");
    }
    for seed in &config.core.seed_projects {
        let project = seed.number;
        let mappings = &seed.policy.permissions;
        let bytes = skein_lib::len_u64(mappings.len())
            .checked_mul(u64::try_from(size_of::<people::PermissionRole>()).expect("type size fits u64"));
        let fits = match bytes {
            Some(bytes) => bytes <= u64::from(limits.journal.transcript_bytes),
            None => false,
        };
        if !fits {
            refused.push(Refused::Permissions { project, bytes }).expect("counted refusals");
        }
    }
    for (index, owner) in config.core.owners.iter().enumerate() {
        if owner.project == people::DEPLOYMENT {
            continue;
        }
        let mut named = false;
        for earlier in config.core.owners.iter().take(index) {
            named |= earlier.project == owner.project;
        }
        let escalates = match seed_policy(&config.core.seed_projects, owner.project) {
            Some(policy) => match policy.escalation_role {
                Some(role) => role <= 3,
                None => false,
            },
            None => false,
        };
        if !named && !escalates {
            refused.push(Refused::Escalation { project: owner.project }).expect("counted refusals");
        }
    }
    let Some(&connector) = config.core.connectors.first() else {
        return refused.into_boxed();
    };
    let mut forge_config = core::mem::replace(
        &mut config.forge,
        temper_engine_domain_forge::Config { push: None, namespace: Box::new([]), writers: Box::new([]) },
    );
    forge_config.namespace = Box::from(config.core.deployment);
    let Ok(_forge) = forge::Domain::new(
        &forge_limits(limits),
        config.core.seed,
        forge_config,
        &config.identities,
        &config.forges,
        config.under_box,
    ) else {
        refused.push(Refused::Forges).expect("counted refusals");
        return refused.into_boxed();
    };
    if !add_configured_requirements(
        &mut config.core.defaults.rules,
        &policy_translate::standing_requirements(connector),
        &limits.authority,
    ) {
        refused.push(Refused::Landing { project: None }).expect("counted refusals");
    }
    for seed in &config.core.seed_projects {
        let bytes = match jig_domain_core::policy_snapshot(
            &seed.policy.policy,
            &seed.policy.permissions,
            &seed.policy.templates,
        ) {
            Some(snapshot) => people::policy_bytes(&snapshot),
            None => None,
        };
        let fits = match bytes {
            Some(bytes) => bytes <= limits.policy_bytes,
            None => false,
        };
        if !fits {
            refused.push(Refused::Policy { project: seed.number, bytes }).expect("counted refusals");
        }
    }
    refused.into_boxed()
}

fn seed_policy(seeds: &[jig_domain_core::SeedProject], project: u32) -> Option<&authority::Policy> {
    for seed in seeds {
        if seed.number == project {
            return Some(&seed.policy.policy);
        }
    }
    None
}

// Augment the binary's defaults before jig constructs authority from Current.
fn add_configured_requirements(
    rules: &mut authority::Rules,
    additions: &[authority::Requirement],
    limits: &authority::Limits,
) -> bool {
    let Some(combined) = policy_translate::combine_requirements(&rules.requirements, additions, limits.requirements)
    else {
        return false;
    };
    rules.requirements = combined;
    authority::valid_rules(rules, limits)
}

// A turn needs its carriers and resource slots before it may be selected by settings.
fn turn_capacity(limits: &Limits) -> Option<&'static [u8]> {
    let members = limits.forge.landing_members;
    if limits.authority.writes < members {
        Some(b"batch: forge.landing_members passes authority.writes")
    } else if limits.forge.resources_per_task <= members {
        Some(b"batch: forge.resources_per_task must hold forge.landing_members + 1")
    } else if limits.forge.holds < limits.forge.landings.saturating_mul(members) {
        Some(b"batch: forge.holds must hold forge.landings * forge.landing_members")
    } else if limits.tasks.holdings < members {
        Some(b"batch: forge.landing_members passes tasks.holdings")
    } else {
        None
    }
}

fn playground_endpoint(settings: &jig_domain_core::Settings, provider: u32) -> Option<u32> {
    for model in &settings.models {
        if model.provider == provider {
            return Some(model.endpoint);
        }
    }
    None
}
