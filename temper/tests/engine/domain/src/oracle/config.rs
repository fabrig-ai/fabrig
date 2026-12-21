//! Fixture-owned restart configuration.
use jig_domain_core as core;
use skein_fake_forge_domain::api as raw;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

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
    engine::Config {
        charter_bindings: config.charter_bindings.clone(),
        host_part: config.host_part,
        kinds_stock: config.kinds_stock.clone(),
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
                agent_run_names: s.agent_run_names.clone(),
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

/// A world's fixture for files at a project's base, never a setting default.
#[derive(Clone, Default)]
pub struct ProjectFiles {
    pub landing: temper_engine_domain_forge::settings::ProjectLanding,
    pub rules: Box<[engine::LandingRule]>,
    pub checks: Box<[temper_engine_domain_forge::RepositoryGates]>,
}

impl ProjectFiles {
    pub fn set_landing(&mut self, landing: temper_landing_fixtures::ProjectLanding) {
        let (landing, gates) = landing.values();
        self.landing = landing;
        self.checks = gates;
    }

    /// Files to lay on a fake home's initial base, with only that repository's checks.
    #[must_use]
    pub fn home_tree(&self, repository: skein_forge::api::Repository) -> Vec<raw::File> {
        let mut tree =
            vec![raw::File { path: temper_protocol_temper_dir::LANDING_TOML.into(), content: self.landing_file() }];
        if let Some(checks) = self.checks.iter().find(|checks| checks.repository == repository) {
            fixture_checks(&mut tree, checks);
        }
        tree
    }

    #[must_use]
    pub fn landing_file(&self) -> Box<[u8]> {
        use jig_domain_authority::Last;
        use std::fmt::Write as _;
        let mut body = String::new();
        for rule in &self.rules {
            let (last, value) = match &rule.pattern.last {
                Last::Open(value) => ("open", value),
                Last::Exact(value) => ("exact", value),
            };
            let segments: Vec<_> = rule.pattern.segments.iter().map(|s| text(s)).collect();
            writeln!(body, "[[rules]]\npattern = {{ segments = {segments:?}, last = '{last}', value = {:?} }}\nenforce = {}\nci = {}\nup_to_date = {}", text(value), rule.enforce, rule.ci, rule.up_to_date).expect("write fixture file");
            if !rule.gates.is_empty() {
                let gates: Vec<_> = rule
                    .gates
                    .iter()
                    .map(|gate| {
                        format!(
                            "{{ number = {}, blocking = {}, freshness = '{}' }}",
                            gate.number,
                            gate.blocking,
                            freshness(gate.freshness)
                        )
                    })
                    .collect();
                writeln!(body, "gates = [{}]", gates.join(", ")).expect("write fixture file");
            }
            if !rule.approvals.is_empty() {
                let approvals: Vec<_> = rule
                    .approvals
                    .iter()
                    .map(|approval| {
                        format!(
                            "{{ role = {}, people = {}, freshness = '{}' }}",
                            approval.role,
                            approval.people,
                            freshness(approval.freshness)
                        )
                    })
                    .collect();
                writeln!(body, "approvals = [{}]", approvals.join(", ")).expect("write fixture file");
            }
        }
        body.push_str(text(&landing_file(&self.landing)));
        body.into_bytes().into_boxed_slice()
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("UTF-8 fixture text")
}

fn freshness(freshness: engine::Freshness) -> &'static str {
    match freshness {
        engine::Freshness::Clean => "clean",
        engine::Freshness::Exact => "exact",
    }
}

#[must_use]
pub fn landing_file(landing: &temper_engine_domain_forge::settings::ProjectLanding) -> Box<[u8]> {
    use std::fmt::Write as _;
    use temper_engine_domain_forge::settings::{Flakes, LandingWait, LandingWay};
    let by = if landing.by == LandingWay::Turn { "turn" } else { "queue" };
    let wait = if landing.wait == LandingWait::Landed { "landed" } else { "cleared" };
    let mut body = format!(
        "[landing]\nby = '{by}'\nbatch = {}\nlanding_attempts = {}\nsign_off = {}\ngate_retries = {}\ngate_timeout_ms = {}\ntier_retries = {}\nverification_bound_ms = {}\nwait = '{wait}'\ncopy_idle_ask_seconds = {}\n",
        landing.batch,
        landing.landing_attempts,
        landing.temper_dir_sign_off,
        landing.gate_retries,
        landing.gate_timeout_ms,
        landing.tier_retries,
        landing.verification_bound_ms,
        landing.copy_idle_ask_seconds
    );
    match landing.flakes {
        Some(Flakes::Never) => body.push_str("flakes = 'none'\n"),
        Some(Flakes::Rerun(n)) => writeln!(body, "flakes = {{ rerun = {n} }}").expect("write fixture file"),
        None => {}
    }
    if let Some(repairs) = &landing.repairs {
        writeln!(
            body,
            "repairs = {{ repair_goals = {}, repair_attempts = {}, repair_deadline_ms = {} }}",
            repairs.goals, repairs.attempts, repairs.deadline_ms
        )
        .expect("write fixture file");
    }
    body.into_bytes().into_boxed_slice()
}

/// Lay the repository's check definitions beside the workflows they name.
pub(crate) fn fixture_checks(tree: &mut Vec<raw::File>, checks: &forge::RepositoryGates) {
    if checks.gates.is_empty() && checks.tiers.is_empty() {
        return;
    }
    tree.push(raw::File { path: temper_protocol_temper_dir::CI_TOML.into(), content: ci_file(checks) });
    for workflow in checks.gates.iter().map(|gate| &gate.workflow).chain(checks.tiers.iter().map(|tier| &tier.workflow))
    {
        let path = skein_lib::bytes::concat(&[b".forgejo/workflows/", workflow]);
        if !tree.iter().any(|file| file.path == path) {
            tree.push(raw::File { path, content: b"on: workflow_dispatch\n".as_slice().into() });
        }
    }
}

/// The fixture's repository checks as the repository file the forge reads.
#[must_use]
pub fn ci_file(checks: &forge::RepositoryGates) -> Box<[u8]> {
    use temper_engine_domain_forge::Follows;
    use temper_engine_domain_forge_tiers::Format;
    use temper_protocol_temper_dir::{CiBranch, CiFile, CiFormat, CiGate, CiReport, CiTier};
    fn format(format: Format) -> CiFormat {
        match format {
            Format::Junit => CiFormat::Junit,
            Format::Lines => CiFormat::Lines,
        }
    }
    temper_landing_fixtures::ci_text(&CiFile {
        gates: checks
            .gates
            .iter()
            .map(|gate| CiGate {
                line: 0,
                name: gate.name.clone(),
                workflow: gate.workflow.clone(),
                ignored: gate.ignored.clone(),
                blocking: gate.blocking,
                base: gate.base,
                report: gate.report.as_ref().map(|report| CiReport {
                    artifact: report.artifact.clone(),
                    format: format(report.format),
                    fuzzy: report.fuzzy.clone(),
                    matched: report.matched.clone(),
                    rest: report.rest.clone(),
                }),
                gate_retries: None,
                gate_timeout_ms: None,
            })
            .collect(),
        tiers: checks
            .tiers
            .iter()
            .map(|tier| CiTier {
                line: 0,
                name: tier.name.clone(),
                workflow: tier.workflow.clone(),
                ignored: tier.ignored.clone(),
                artifact: tier.artifact.clone(),
                format: format(tier.format),
                results: None,
                branch: match &tier.follows {
                    Follows::Landing => CiBranch::Landing,
                    Follows::Goals => CiBranch::Goals,
                    Follows::Branch(branch) => CiBranch::Named(branch.clone()),
                },
                span_ms: tier.span.map_or(0, skein_lib::Duration::as_millis),
                description: (!tier.description.is_empty()).then(|| tier.description.clone()),
                tier_retries: None,
            })
            .collect(),
    })
}
