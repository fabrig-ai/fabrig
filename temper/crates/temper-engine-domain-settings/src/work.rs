//! Settings offered to work at the accepted revision (domain/ways/README.md, 4–5).
pub mod offer_exits;
pub mod resolution;

use alloc::boxed::Box;
use jig_domain_contract::settings;
use jig_domain_core_vocabulary::{ProjectCharters, Template, authority::Rules};
use skein_lib::{List, Map};
use temper_engine_domain_ways::work::models::{Offer, Offers, View};

#[derive(Debug, Hash)]
pub struct WorkSettings {
    accepted: bool,
    offered: Offers,
    rules: Rules,
    templates: Box<[Template]>,
    projects: Box<[Project]>,
    sets: Map<(u32, u64), ProjectCharters>,
}

#[derive(Debug, Hash)]
struct Project {
    number: u32,
    name: Option<Box<str>>,
    templates: Box<[jig_domain_contract::ops::party::TemplateOverride]>,
}

impl WorkSettings {
    #[must_use]
    pub fn new(defaults: &jig_domain_core_vocabulary::settings::Defaults) -> Self {
        let mut offered = Offers::new();
        for charter in &defaults.charters {
            offered.push(charter);
        }
        Self {
            accepted: false,
            offered: offered.compact(),
            rules: defaults.rules.clone(),
            templates: Box::default(),
            projects: Box::default(),
            sets: Map::uncapped(),
        }
    }

    pub fn revision(&mut self, facts: &settings::Facts) {
        let mut offered = Offers::new();
        for charter in &facts.current.charters {
            if let Some(charter) = &charter.offered {
                offered.push(charter);
            }
        }
        self.offered = offered.compact();
        self.rules.clone_from(&facts.current.rules);
        self.templates.clone_from(&facts.current.templates);
        let mut projects = List::uncapped();
        self.sets = Map::uncapped();
        for project in &facts.projects {
            projects
                .push(Project {
                    number: project.number,
                    name: project.name.clone(),
                    templates: project.template_overrides.clone(),
                })
                .expect("one per project");
            if let Some(set) = &project.charter_set {
                self.keep(set.as_ref().clone());
            }
            for set in &project.older_charter_sets {
                self.keep(set.clone());
            }
        }
        self.projects = projects.into_boxed();
        self.accepted = true;
    }

    pub fn keep(&mut self, set: ProjectCharters) {
        self.sets.insert((set.project, set.revision), set).expect("bounded by projects and live work");
    }

    pub fn erase(&mut self, project: u32, revision: u64) {
        drop(self.sets.remove(&(project, revision)));
    }

    #[must_use]
    pub fn set(&self, project: u32, revision: u64) -> Option<&ProjectCharters> {
        self.sets.get(&(project, revision))
    }

    #[must_use]
    pub fn newest(&self, project: u32) -> u64 {
        match self.sets.range((project, 0)..=(project, u64::MAX)).next_back() {
            Some((&(_, revision), _)) => revision,
            None => 0,
        }
    }

    #[must_use]
    pub fn project_name(&self, project: u32) -> Option<&[u8]> {
        Some(self.project(project)?.name.as_deref()?.as_bytes())
    }

    #[expect(clippy::manual_find, reason = "step code scans project settings without a closure")]
    fn project(&self, project: u32) -> Option<&Project> {
        for facts in &self.projects {
            if facts.number == project {
                return Some(facts);
            }
        }
        None
    }

    #[must_use]
    pub fn minimum_spend(&self) -> u64 {
        assert!(self.accepted, "work follows the settings revision notice");
        self.rules.minimum_run_spend
    }

    #[must_use]
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    #[expect(clippy::manual_find, reason = "step code scans templates without a closure")]
    #[must_use]
    pub fn template(&self, number: u32) -> Option<&Template> {
        for template in &self.templates {
            if template.number == number {
                return Some(template);
            }
        }
        None
    }

    #[must_use]
    pub fn project_templates(&self, project: u32) -> Box<[Template]> {
        let overrides = match self.project(project) {
            Some(facts) => facts.templates.as_ref(),
            None => &[],
        };
        jig_domain_core_vocabulary::settings::templates::merged(&self.templates, overrides)
    }

    #[must_use]
    pub fn charters(&self) -> View<'_> {
        if self.accepted { self.offered.view() } else { View::EMPTY }
    }

    #[must_use]
    pub fn charter(&self, number: u32) -> Option<Offer<'_>> {
        self.charters().get(number)
    }

    // Forge decisions can read the supplied defaults during restore, before work can use them.
    #[must_use]
    pub fn offered(&self, number: u32) -> Option<Offer<'_>> {
        self.offered.view().get(number)
    }

    #[must_use]
    pub fn offered_named(&self, name: &[u8]) -> Option<u32> {
        self.offered.first_named(name)
    }

    #[must_use]
    pub fn charter_named(&self, name: &[u8]) -> Option<u32> {
        Some(self.charters().named(name)?.number())
    }
}

#[must_use]
pub fn policy<'a>(
    kept: &'a WorkSettings,
    forge: &'a temper_engine_domain_forge::Domain,
    models: &'a [jig_domain_core_vocabulary::Model],
    context: &'a jig_domain_contract::ops::RunContext,
    (task, exit): (u64, Option<&'a [u8]>),
) -> temper_engine_domain_ways::work::change::Policy<'a> {
    let mut revision = None;
    let mut work = None;
    if task == context.task {
        revision = context.work_charters;
        if let Some(recipes) = context.recipes.as_deref() {
            work = Some(recipes.name.as_ref());
        }
    } else {
        for ancestor in &context.lineage {
            if ancestor.task == task {
                if let Some(binding) = &ancestor.work {
                    revision = Some(binding.charters);
                    work = Some(binding.name.as_ref());
                }
                break;
            }
        }
        if work.is_none()
            && let Some(holder) = forge.holding_context(task).or(forge.procedure_context(task))
        {
            revision = holder.work_charters;
            if let Some(recipes) = holder.recipes.as_deref() {
                work = Some(recipes.name.as_ref());
            }
        }
    }
    temper_engine_domain_ways::work::change::Policy {
        charters: kept.charters(),
        reviewer: forge.deployment_charters().reviewer.as_ref(),
        models,
        set: kept.set(
            context.project,
            match revision {
                Some(revision) => revision,
                None => kept.newest(context.project),
            },
        ),
        work,
        exit,
    }
}
