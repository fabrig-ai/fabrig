//! Resolve repair settings at each start (temper/docs/design/domain/red-repairs.md, 7).
use jig_domain_contract::settings::Facts;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge::settings::Repairs;

pub fn restored_repairs(facts: &Facts, forge: &mut forge::Domain, spec_bytes: u32) {
    for project in &facts.projects {
        let project = project.number;
        let Some(landing) = forge.landing_settings(project) else { continue };
        let Some(settings) = &landing.repairs else { continue };
        let resolved = if spec_bytes < 8_192 {
            Err(b"tasks.spec_bytes".as_slice())
        } else {
            Ok(Repairs { goals: settings.goals, attempts: settings.attempts, deadline_ms: settings.deadline_ms })
        };
        forge.take_project_repairs(project, resolved);
    }
}
