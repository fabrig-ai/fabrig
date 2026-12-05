//! Project names and configured-policy creation (domain/people/acts.md, 1–3; domain/model.md, 6.1).
use super::{deletion::Deletions, visibility::Visibility};
use crate::{Core, Family, Limits, acts, admission::policy, fresh};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use skein_lib::{List, Map, Queue};

/// The core's project state (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub struct Projects {
    numbers: List<u32>,
    names: Map<u32, Box<str>>,
    reserved: &'static [&'static str],
    permission_roles: Map<u32, Box<[people::PermissionRole]>>,
    template_overrides: Map<u32, Box<[people::TemplateOverride]>>,
    visibility: Visibility,
    deletions: Deletions,
}

impl Projects {
    pub(crate) fn new(limits: &Limits, reserved: &'static [&'static str]) -> Self {
        let projects = limits.authority.projects;
        Self {
            numbers: List::with_capacity(projects),
            names: Map::with_capacity(projects),
            reserved,
            permission_roles: Map::with_capacity(projects),
            template_overrides: Map::with_capacity(projects),
            visibility: Visibility::new(projects),
            deletions: Deletions::new(limits.people.projects),
        }
    }

    /// The project numbers, in admission order.
    #[must_use]
    pub fn numbers(&self) -> &List<u32> {
        &self.numbers
    }

    fn open(&self, project: u32) -> bool {
        self.numbers.as_slice().contains(&project) && !self.deletions.contains(project)
    }

    fn occupied(&self) -> u32 {
        // A kept deletion holds its place even after its roles and policy are erased.
        self.numbers.len().saturating_add(self.deletions.len())
    }

    pub(crate) fn policy_room(&self) -> [(u32, u32); 4] {
        [
            (self.numbers.len(), self.numbers.capacity()),
            (self.names.len(), self.names.capacity()),
            (self.permission_roles.len(), self.permission_roles.capacity()),
            (self.template_overrides.len(), self.template_overrides.capacity()),
        ]
    }

    pub(crate) fn name(&self, project: u32) -> Option<&str> {
        match self.names.get(&project) {
            Some(name) => Some(name),
            None => None,
        }
    }

    pub(crate) fn named_projects(&self) -> Box<[(u32, Box<str>)]> {
        let mut names = List::with_capacity(self.names.len());
        for (&number, name) in &self.names {
            names.push((number, name.clone())).expect("one name per project");
        }
        names.into_boxed()
    }

    fn check_name(&self, except: Option<u32>, name: &str) -> Result<(), people::Refusal> {
        for (&other, held) in &self.names {
            if Some(other) != except && people::same_name(held, name) {
                return Err(people::Refusal::NameTaken);
            }
        }
        Ok(())
    }

    /// Loading permits a freed name beside its new holder; only open names must be unique.
    pub(crate) fn duplicate_name(&self) -> Option<u32> {
        for (&project, name) in &self.names {
            if self.check_name(Some(project), name).is_err() {
                return Some(project);
            }
        }
        None
    }

    fn rename(&mut self, project: u32, name: Box<str>) -> Result<(), people::Refusal> {
        self.name_shape(&name)?;
        self.check_name(Some(project), &name)?;
        self.names.insert(project, name).expect("existing project's name");
        Ok(())
    }

    fn name_shape(&self, name: &str) -> Result<(), people::Refusal> {
        match people::name_rule(name, self.reserved) {
            Some(rule) => Err(people::Refusal::NotWellFormed { at: 0, why: people::Malformed::Name(rule) }),
            None => Ok(()),
        }
    }

    pub(crate) fn permissions(&self, project: u32) -> Option<&[people::PermissionRole]> {
        match self.permission_roles.get(&project) {
            Some(roles) => Some(roles),
            None => None,
        }
    }

    pub(crate) fn overrides(&self, project: u32) -> Option<&[people::TemplateOverride]> {
        match self.template_overrides.get(&project) {
            Some(entries) => Some(entries),
            None => None,
        }
    }

    pub(crate) fn add(
        &mut self,
        project: u32,
        name: Box<str>,
        permissions: Box<[people::PermissionRole]>,
        templates: Box<[people::TemplateOverride]>,
    ) {
        self.numbers.push(project).expect("admitted project number");
        self.names.insert(project, name).expect("admitted project name");
        self.replace_policy(project, permissions, templates);
    }

    pub(crate) fn replace_policy(
        &mut self,
        project: u32,
        permissions: Box<[people::PermissionRole]>,
        templates: Box<[people::TemplateOverride]>,
    ) {
        assert!(self.permission_roles.insert(project, permissions).is_ok(), "admitted permission policy");
        assert!(self.template_overrides.insert(project, templates).is_ok(), "admitted template policy");
    }

    pub(crate) fn remove_policy(&mut self, project: u32) {
        drop(self.permission_roles.remove(&project));
        drop(self.template_overrides.remove(&project));
    }

    pub(crate) fn hide(&mut self, project: u32) {
        let mut numbers = List::with_capacity(self.numbers.capacity());
        for &other in &self.numbers {
            if other != project {
                numbers.push(other).expect("existing project count");
            }
        }
        self.numbers = numbers;
        drop(self.names.remove(&project));
    }

    pub(crate) fn visibility(&self) -> &Visibility {
        &self.visibility
    }

    pub(crate) fn visibility_mut(&mut self) -> &mut Visibility {
        &mut self.visibility
    }

    pub(crate) fn deletions(&self) -> &Deletions {
        &self.deletions
    }

    pub(crate) fn deletions_mut(&mut self) -> &mut Deletions {
        &mut self.deletions
    }

    /// Seed a number in a test world whose authority and roster are arranged separately.
    /// # Errors
    /// Returns the number when the project list is full.
    #[doc(hidden)]
    pub fn add_fixture_number(&mut self, project: u32) -> Result<(), u32> {
        self.numbers.push(project)
    }
}

#[cfg(test)]
impl Projects {
    pub(crate) fn reset_fixture_tables(&mut self, bounds: [Option<u32>; 4]) {
        let [numbers, names, permissions, templates] = bounds;
        if let Some(bound) = numbers {
            self.numbers = List::with_capacity(bound);
        }
        if let Some(bound) = names {
            self.names = Map::with_capacity(bound);
        }
        if let Some(bound) = permissions {
            self.permission_roles = Map::with_capacity(bound);
        }
        if let Some(bound) = templates {
            self.template_overrides = Map::with_capacity(bound);
        }
    }

    pub(crate) fn clear_fixture_numbers(&mut self) {
        self.numbers.clear();
    }

    pub(crate) fn seed_fixture_project(&mut self, project: u32, name: &str) {
        self.add_fixture_number(project).expect("fixture project number");
        self.names.insert(project, Box::from(name)).expect("fixture project name");
    }

    pub(crate) fn seed_fixture_policy_rows(&mut self, old: Projects) {
        for &project in &old.numbers {
            self.add_fixture_number(project).expect("fixture project number");
        }
        for (&project, name) in &old.names {
            self.names.insert(project, name.clone()).expect("fixture project name");
        }
        self.permission_roles = old.permission_roles;
        self.template_overrides = old.template_overrides;
    }

    pub(crate) fn set_fixture_permissions(&mut self, project: u32, permissions: Option<Box<[people::PermissionRole]>>) {
        if let Some(permissions) = permissions {
            self.permission_roles.insert(project, permissions).expect("fixture permissions");
        } else {
            drop(self.permission_roles.remove(&project));
        }
    }
}

pub(crate) struct Made {
    pub(crate) project: u32,
    pub(crate) name: Box<str>,
    pub(crate) policy: people::PolicyValue,
}

impl Core {
    /// Whether a project takes requests (jig/docs/design/domain/people/acts.md, 2, "Closed at once").
    #[must_use]
    pub fn open_project(&self, project: u32) -> bool {
        self.projects.open(project)
    }

    pub(crate) fn rename(
        &mut self,
        limits: &Limits,
        person: u64,
        project: u32,
        name: Box<str>,
    ) -> Result<(), people::Refusal> {
        self.role_allowed_for(person, project, limits.tasks.tree_tasks, acts::Act::Rename)?;
        self.projects.rename(project, name)
    }

    pub(crate) fn make_project(
        &mut self,
        limits: &Limits,
        maker: u64,
        name: Box<str>,
        number: u32,
    ) -> Result<Made, people::Refusal> {
        let held = self.people.role(maker, people::DEPLOYMENT);
        if held != Some(people::Role::Owner) {
            return Err(people::Refusal::Role { held });
        }
        self.projects.name_shape(&name)?;
        let configured = self.settings.current().policy(number).ok_or(people::Refusal::Unknown)?;
        let occupied = self.projects.occupied();
        // People also holds the deployment's roster, which is not a project.
        let project_limit = limits.authority.projects.min(limits.people.projects.saturating_sub(1));
        if occupied >= project_limit
            || !self.people.project_room()
            || limits.people.holdings == 0
            || self.counters.deployment.projects >= u64::from(u32::MAX)
        {
            return Err(people::Refusal::Limit { which: people::LimitKind::Projects });
        }
        self.projects.check_name(None, &name)?;
        let value = policy::snapshot(&configured.policy, &configured.permissions, &configured.templates)
            .expect("checked configured policy snapshot");
        let policy = configured.policy.clone();
        let permissions = configured.permissions.clone();
        let templates = configured.templates.clone();
        let project = u32::try_from(fresh(&mut self.counters, Family::Project).expect("project room checked"))
            .expect("project number room checked");
        let mut facts = Queue::uncapped();
        crate::routing::step::step_authority(self, authority::Event::Policy { project, policy }, &mut facts);
        assert!(facts.pop() == Some(authority::PolicyFact::Added { project }), "checked configured policy admission");
        self.projects.add(project, name.clone(), permissions, templates);
        Ok(Made { project, name, policy: value })
    }
}
