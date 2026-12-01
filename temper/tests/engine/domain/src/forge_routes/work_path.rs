//! Inspection of the bound work recipe and the project's path in domain worlds.
use super::World;
use jig_domain_contract::parts::WorkspacePolicy;
use jig_domain_core::test_access;
use jig_domain_core::{
    Core,
    documents::Text,
    reads::{CharterFacts, ModelFacts, ProjectFacts, SettingsWindow},
    settings::{Setting, Value},
};
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain::ways;
use temper_engine_domain_translate::project_ways;

impl World {
    #[must_use]
    pub fn ways_inputs(&self, project: u32, sign_in: u64) -> Option<ways::Inputs> {
        let core = test_access::core(self.root.test_engine());
        let party = core.people.sign_in_person(sign_in)?;
        let facts = facts(core, project, party)?;
        Some(project_ways::inputs(
            &facts,
            self.root.forge(),
            *self.restart_config.core.connectors.first()?,
            project,
            core.people.kind(party)?,
            &[],
            None,
            None,
        ))
    }

    #[must_use]
    pub fn work_path(&self, root: u64, party: u64, repository: Option<&[u8]>) -> Option<ways::Path> {
        let core = test_access::core(self.root.test_engine());
        let forge = self.root.forge();
        let work = test_access::core(self.root.test_engine()).tasks.work_record(root)?;
        if work.root != root {
            return None;
        }
        let reviewer = core.charter(forge.charters().review);
        let set = core.project_charter_set(work.project, work.charters);
        let start = ways::way_start(&work.recipes, &work.start, reviewer, set)?;
        let repositories = forge.readable_repositories(work.project);
        let mut named = None;
        if let Some(name) = repository {
            let mut matching =
                repositories.iter().filter(|row| [row.owner.as_ref(), b"/", row.name.as_ref()].concat() == name);
            let row = matching.next()?;
            if matching.next().is_some() {
                return None;
            }
            named = Some(row);
        }
        let facts = facts(core, work.project, party)?;
        let kind = core.people.kind(party)?;
        let mut inputs = project_ways::inputs(
            &facts,
            forge,
            *self.restart_config.core.connectors.first()?,
            work.project,
            kind,
            &[],
            named,
            None,
        );
        inputs.start = ways::Start::Way(Box::new(start));
        Some(ways::derive(&inputs))
    }
}

fn facts(core: &Core, project: u32, party: u64) -> Option<ProjectFacts> {
    let role = core.people.role(party, project)?;
    let policy = core.authority.policy(project)?.clone();
    let allowed = policy
        .roles
        .iter()
        .find(|row| row.number == role.number())
        .map_or(tasks::Models::NONE, |row| tasks::Models::Named(row.authority.models.bits()));
    let mut members = List::uncapped();
    for member in core.people.project_members(project).unwrap_or_default() {
        let identity = core.people.identity(member.person)?;
        members
            .push(jig_domain_core::documents::Member {
                party: member.person,
                kind: core.people.kind(member.person)?,
                role: member.role,
                login: Text { bytes: identity.login.clone(), cut: false },
                name: Text { bytes: identity.name.clone(), cut: false },
            })
            .expect("fixture facts fit");
    }
    let mut charters = List::uncapped();
    for line in &jig_domain_core::documents::settings_inventory(core).settings {
        let Setting::Charter(number) = line.setting else { continue };
        let Some(charter) = core.charter(number) else { continue };
        let policy = &charter.policy;
        charters
            .push(CharterFacts {
                number,
                name: charter.name.clone(),
                workspace: WorkspacePolicy {
                    tools: policy.tools,
                    inspect: policy.inspect,
                    modify: policy.modify,
                    shell: policy.shell,
                },
                agents: policy.agents,
                instructions: Text { bytes: policy.instructions.clone(), cut: false },
                model: policy.model.clone(),
                alternatives: policy.alternatives.clone(),
                rest: charter.rest,
                wake: charter.wake,
            })
            .expect("fixture facts fit");
    }
    let mut models = List::uncapped();
    for (at, model) in core.settings.configured().models.iter().enumerate() {
        if model.is_hole() {
            continue;
        }
        let index = u8::try_from(at).expect("bounded model index");
        let (shown, withdrawn) = match core.settings.current().value(Setting::Model(u32::from(index) + 1)) {
            Some(Value::Model(row)) => (row.shown.clone(), row.withdrawn),
            _ => (None, false),
        };
        models.push(ModelFacts { index, model: model.clone(), shown, withdrawn }).expect("fixture facts fit");
    }
    Some(ProjectFacts {
        role,
        members,
        policy,
        templates: core.project_templates(project),
        charters,
        models,
        offer: core.offer(tasks::Payer::Party(party), project, allowed),
        settings: SettingsWindow { newest: core.settings.current().newest(), oldest: 0 },
        application_settings: List::with_capacity(0),
    })
}
