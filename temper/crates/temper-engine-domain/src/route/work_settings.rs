//! Settings offered to work at the accepted revision (domain/ways/README.md, 4–5).
use alloc::boxed::Box;
use jig_domain_contract::settings::{self, Charter, ProjectCharters, Template};
use skein_lib::Map;

#[derive(Debug, Hash)]
pub(crate) struct WorkSettings {
    current: Option<Box<settings::Values>>,
    projects: Box<[settings::Project]>,
    sets: Map<(u32, u64), ProjectCharters>,
}

impl WorkSettings {
    pub(crate) fn new() -> Self {
        Self { current: None, projects: Box::default(), sets: Map::uncapped() }
    }

    pub(super) fn revision(&mut self, facts: &settings::Facts) {
        self.current = Some(Box::new(facts.current.clone()));
        self.projects.clone_from(&facts.projects);
        self.sets = Map::uncapped();
        for project in &mut self.projects {
            if let Some(set) = project.charter_set.take() {
                self.sets.insert((set.project, set.revision), *set).expect("one current set per project");
            }
            for set in core::mem::replace(&mut project.older_charter_sets, Box::new([])) {
                self.sets.insert((set.project, set.revision), set).expect("bounded by live work");
            }
        }
    }

    pub(super) fn keep(&mut self, set: ProjectCharters) {
        self.sets.insert((set.project, set.revision), set).expect("bounded by projects and live work");
    }

    pub(super) fn erase(&mut self, project: u32, revision: u64) {
        drop(self.sets.remove(&(project, revision)));
    }

    pub(crate) fn set(&self, project: u32, revision: u64) -> Option<&ProjectCharters> {
        self.sets.get(&(project, revision))
    }

    pub(crate) fn newest(&self, project: u32) -> u64 {
        match self.sets.range((project, 0)..=(project, u64::MAX)).next_back() {
            Some((&(_, revision), _)) => revision,
            None => 0,
        }
    }

    pub(super) fn project_name(&self, project: u32) -> Option<&[u8]> {
        Some(self.project(project)?.name.as_deref()?.as_bytes())
    }

    #[expect(clippy::manual_find, reason = "step code scans project settings without a closure")]
    fn project(&self, project: u32) -> Option<&settings::Project> {
        for facts in &self.projects {
            if facts.number == project {
                return Some(facts);
            }
        }
        None
    }

    pub(super) fn minimum_spend(&self) -> u64 {
        self.current.as_deref().expect("work follows the settings revision notice").rules.minimum_run_spend
    }

    #[expect(clippy::manual_find, reason = "step code scans templates without a closure")]
    pub(super) fn template(&self, number: u32) -> Option<&Template> {
        for template in &self.current.as_deref()?.templates {
            if template.number == number {
                return Some(template);
            }
        }
        None
    }

    pub(super) fn project_templates(&self, project: u32) -> Box<[Template]> {
        let Some(current) = &self.current else { return Box::new([]) };
        let overrides = match self.project(project) {
            Some(facts) => facts.template_overrides.as_ref(),
            None => &[],
        };
        jig_domain_core::settings::templates::merged(&current.templates, overrides)
    }

    pub(crate) fn charters(&self) -> &[settings::CharterFacts] {
        match &self.current {
            Some(current) => &current.charters,
            None => &[],
        }
    }

    pub(crate) fn charter(&self, number: u32) -> Option<&Charter> {
        for charter in self.charters() {
            if charter.made.number == number {
                return charter.offered.as_deref();
            }
        }
        None
    }

    pub(crate) fn charter_named(&self, name: &[u8]) -> Option<u32> {
        let mut lowest = None;
        for facts in self.charters() {
            if let Some(charter) = &facts.offered
                && charter.name.as_deref() == Some(name)
            {
                lowest = Some(match lowest {
                    Some(old) => u32::min(old, charter.number),
                    None => charter.number,
                });
            }
        }
        lowest
    }
}

/// Select the held binding, not today's set, even when the held revision is zero.
pub(super) fn policy<'a>(
    domain: &'a super::Domain,
    context: &'a jig_domain_contract::ops::RunContext,
    (task, exit): (u64, Option<&'a [u8]>),
) -> temper_engine_domain_ways::work::change::Policy<'a> {
    let kept = &domain.work_settings;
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
            && let Some(holder) = domain.forge.holding_context(task).or(domain.forge.procedure_context(task))
        {
            revision = holder.work_charters;
            if let Some(recipes) = holder.recipes.as_deref() {
                work = Some(recipes.name.as_ref());
            }
        }
    }
    temper_engine_domain_ways::work::change::Policy {
        charters: kept.charters(),
        models: &domain.models,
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
