//! Forge settings and nested-path checks in the shared `.temper/` judgement
//! (temper/docs/design/protocol/ci-file.md, 5; temper/docs/design/protocol/landing-file.md, 5;
//! temper/docs/design/protocol/way-file.md, 9).
use crate::{Domain, Limits, Repository, ci_checks, settings::Bounds};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::ProjectCharter;
use skein_forge::api;
use skein_lib::{Decimal, List, Set, bytes, len_u64};
use temper_engine_domain_ways::{self as ways, Inputs, NESTED_STOPS, Start, candidate_start, offered_stop_count};
use temper_protocol_temper_dir::{
    DeploymentCharters, Fault, Holding, Into, Reading, Verdict, WaysToml, judge_files, judge_files_with_omissions,
    read_way, read_ways_toml,
};

use crate::DotTemperRevision;

/// Judge a whole tree at an adopted repository as the landing check does.
#[must_use]
pub fn judge_tree(
    d: &Domain,
    provider: api::Repository,
    reading: &Reading,
    limits: &Limits,
    laid_on: Option<&Reading>,
) -> Verdict {
    judge_tree_report(d, provider, reading, limits, laid_on, false).0
}

fn judge_tree_report(
    d: &Domain,
    provider: api::Repository,
    reading: &Reading,
    limits: &Limits,
    laid_on: Option<&Reading>,
    track_omitted: bool,
) -> (Verdict, Set<Box<[u8]>>) {
    let faults = read_way_faults(d, provider, reading);
    let home = super::home(d, provider);
    let deployment = d.deployment_charters();
    let ci_faults = tree_ci_faults(reading, provider, limits);
    let bounds = Bounds::from_forge(limits);
    if track_omitted {
        reading.judge_with_omissions(home, deployment, &bounds, faults.as_slice(), ci_faults, laid_on)
    } else {
        let verdict = reading.judge_with_ci_faults(home, deployment, &bounds, faults.as_slice(), ci_faults, laid_on);
        (verdict, Set::with_capacity(0))
    }
}

fn tree_ci_faults(reading: &Reading, provider: api::Repository, limits: &Limits) -> Box<[Fault]> {
    if let Some(file) = reading.ci_file() {
        ci_checks(file, provider, limits).err().unwrap_or_default()
    } else {
        reading.ci_format_faults()
    }
}

fn read_way_faults(d: &Domain, provider: api::Repository, reading: &Reading) -> List<Fault> {
    let deployment = d.deployment_charters();
    let Some(defaults) = reading.method_file(ways::work::offers::WAYS_TOML) else {
        return List::uncapped();
    };
    let Ok(defaults) = read_ways_toml(defaults) else {
        return List::uncapped();
    };
    let repository = d.repository(provider).expect("the reader reads an adopted repository");
    let read_files = reading.method_files();
    let mut files = List::with_capacity(u32::try_from(read_files.len()).expect("bounded method files"));
    for file in &read_files {
        files.push((file.path.as_ref(), file.bytes.as_ref())).expect("one entry per file");
    }
    way_faults(d, repository, files.as_slice(), &defaults, deployment, reading.delivery_hook())
}

impl Domain {
    /// Judge the project's retained revision without a forge read or hook files.
    #[must_use]
    pub fn judge_temper_revision(&self, revision: &DotTemperRevision, deployment: &DeploymentCharters) -> Verdict {
        let files = revision_files(revision);
        let faults = retained_way_faults(self, revision, files.as_slice(), deployment);
        let bounds = Bounds::from_forge(&self.landing.limits);
        judge_files(files.as_slice(), deployment, &bounds, faults.as_slice())
    }

    /// Judge a copy's whole tree laid on its home's last good revision, tracking omitted faults.
    #[must_use]
    pub fn judge_temper_copy(
        &self,
        last: &DotTemperRevision,
        reading: &Reading,
        limits: &Limits,
    ) -> (Verdict, Set<Box<[u8]>>) {
        let files = revision_files(last);
        let below = Reading::from_files(files.as_slice());
        judge_tree_report(self, last.home, reading, limits, Some(&below), true)
    }

    /// Judge a batch against the last good tree, noting way faults past the report cap.
    #[must_use]
    pub fn judge_temper_revision_with_omissions(&self, revision: &DotTemperRevision) -> (Verdict, Set<Box<[u8]>>) {
        let deployment = self.deployment_charters();
        let files = revision_files(revision);
        let faults = retained_way_faults(self, revision, files.as_slice(), deployment);
        let laid_on = if let Some(last) = self.temper_revision(revision.project) {
            revision_files(last)
        } else {
            List::with_capacity(0)
        };
        let bounds = Bounds::from_forge(&self.landing.limits);
        judge_files_with_omissions(files.as_slice(), deployment, &bounds, faults.as_slice(), laid_on.as_slice())
    }
}

/// The paths and bytes of a retained tree, used by judgement and drawing.
#[must_use]
pub fn revision_files(revision: &DotTemperRevision) -> List<(&[u8], &[u8])> {
    let mut files = List::with_capacity(u32::try_from(revision.files.len()).expect("bounded revision files"));
    for file in &revision.files {
        files.push((file.path.as_ref(), file.bytes.as_ref())).expect("one entry per file");
    }
    files
}

fn retained_way_faults(
    domain: &Domain,
    revision: &DotTemperRevision,
    files: &[(&[u8], &[u8])],
    deployment: &DeploymentCharters,
) -> List<Fault> {
    let mut defaults = None;
    for &(path, text) in files {
        if path == ways::work::offers::WAYS_TOML {
            defaults = read_ways_toml(text).ok();
        }
    }
    if let Some(defaults) = defaults
        && let Some(repository) = domain.home(revision.project)
    {
        way_faults(
            domain,
            repository,
            files,
            &defaults,
            deployment,
            revision.home == repository.provider && revision.delivery_hook,
        )
    } else {
        List::uncapped()
    }
}

fn way_faults(
    d: &Domain,
    repository: &Repository,
    files: &[(&[u8], &[u8])],
    defaults: &WaysToml,
    deployment: &DeploymentCharters,
    delivery_hook: bool,
) -> List<Fault> {
    let mut charters = None;
    let mut inputs = None;
    let mut faults = List::uncapped();
    for &(path, body) in files {
        let Some(name) = path.strip_prefix(b".temper/ways/") else { continue };
        let Some(name) = name.strip_suffix(b".toml") else { continue };
        let Ok(way) = read_way(name, body) else { continue };
        if !has_nested(&way) {
            continue;
        }
        if charters.is_none() {
            charters = Some(project_charters(files));
        }
        let charters = charters.as_deref().expect("tree charters read once");
        let Some(start) = candidate_start(&way, defaults, deployment.reviewer.as_ref(), charters) else { continue };
        if inputs.is_none() {
            inputs = Some(floor(d, repository));
        }
        let inputs = inputs.as_mut().expect("project floor gathered once");
        inputs.start = Start::Way(Box::new(start));
        let count = offered_stop_count(inputs, delivery_hook);
        if count > NESTED_STOPS
            && let Start::Way(start) = &inputs.start
        {
            for recipe in start.nested_recipes() {
                faults.push(path_fault(path, recipe, count)).expect("one fault per nested recipe");
            }
        }
    }
    faults
}

fn has_nested(way: &temper_protocol_temper_dir::Way) -> bool {
    for recipe in &way.tasks {
        if recipe.holds == Some(Holding::Branch) && recipe.into == Some(Into::Parent) {
            return true;
        }
    }
    false
}

/// Read the project charters in a method tree for judgement or path derivation.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the shared project charter parser takes UTF-8 text")]
pub fn project_charters(files: &[(&[u8], &[u8])]) -> Box<[ProjectCharter]> {
    let mut charters = List::uncapped();
    for &(path, body) in files {
        let Some(name) = path.strip_prefix(b".temper/charters/") else { continue };
        let Some(name) = name.strip_suffix(b".md") else { continue };
        if let Ok(text) = core::str::from_utf8(body)
            && let Ok(charter) = temper_protocol_temper_dir::read_project_charter(name, text)
        {
            charters.push(charter).expect("one charter per read file");
        }
    }
    charters.into_boxed()
}

fn floor(d: &Domain, repository: &Repository) -> Inputs {
    let project = repository.project;
    let charters = d.charters();
    Inputs {
        branch: repository.landing.clone(),
        repository: Some(d.path_repository(repository, false)),
        rules: d.landing_rules(project),
        sets: Box::default(),
        start: Start::Chat,
        producer: charters.change,
        reviewer: charters.review,
        by: d.landing_way(project),
        // Neither the reader's role nor the agents' card text changes which stops are drawn.
        roles: Box::default(),
        agents: Box::default(),
        card_charters: ways::CardCharters::empty(),
    }
}

fn path_fault(path: &[u8], recipe: &[u8], count: usize) -> Fault {
    Fault {
        path: path.into(),
        line: 0,
        why: bytes::concat(&[
            b"`",
            recipe,
            b"`'s path into its parent's branch takes ",
            Decimal::of(len_u64(count)).as_bytes(),
            b" stops; a nested path holds at most ",
            Decimal::of(len_u64(NESTED_STOPS)).as_bytes(),
        ]),
    }
}

impl Domain {
    /// The repository floor of a work's path (temper/docs/design/domain/forge/change/branch-path.md, 1).
    #[must_use]
    pub fn path_repository(&self, repository: &Repository, other: bool) -> ways::Repository {
        let mut workflows = List::uncapped();
        let checks = self.repository_gates(repository.project, repository.provider);
        for workflow in &repository.workflows {
            let mut dispatched = false;
            if let Some(checks) = checks {
                for gate in &checks.gates {
                    dispatched |= workflow == &gate.workflow;
                }
                for tier in &checks.tiers {
                    dispatched |= workflow == &tier.workflow;
                }
            }
            if !dispatched {
                workflows.push(workflow.clone()).expect("repository workflows");
            }
        }
        let mut gates = List::uncapped();
        let mut tiers = List::uncapped();
        if let Some(checks) = checks {
            for gate in &checks.gates {
                gates.push(gate.name.clone()).expect("configured test gates");
            }
            for tier in &checks.tiers {
                if other && tier.follows == crate::Follows::Landing {
                    continue;
                }
                tiers
                    .push(ways::Tier {
                        name: tier.name.clone(),
                        follows: tier.follows.clone(),
                        description: tier.description.clone(),
                    })
                    .expect("configured tiers");
            }
        }
        ways::Repository {
            host: repository.host.clone(),
            owner: repository.owner.clone(),
            name: repository.name.clone(),
            ci: repository.ci,
            checks: repository.checks.clone(),
            contexts: match &repository.protection {
                crate::Protection::Rule(rule) => rule.contexts.clone(),
                crate::Protection::Unknown | crate::Protection::Absent => Box::default(),
            },
            workflows: workflows.into_boxed(),
            gates: gates.into_boxed(),
            tiers: tiers.into_boxed(),
        }
    }
}
