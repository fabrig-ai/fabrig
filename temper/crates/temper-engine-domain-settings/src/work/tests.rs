use super::WorkSettings;
use jig_domain_contract::ops::party::TemplateOverride;
use jig_domain_contract::settings::{Facts, Project};
use jig_domain_core_vocabulary::Template;
use jig_domain_core_vocabulary::tasks::TemplateDeadline;
use skein_lib::Duration;

const GOAL: u32 = 2;

fn goal_shape(templates: &[Template]) -> (TemplateDeadline, Option<u32>) {
    for template in templates {
        if template.number == GOAL {
            return (template.deadline, template.tracked);
        }
    }
    panic!("the goal shape")
}

fn project(number: u32, templates: Box<[TemplateOverride]>) -> Project {
    Project {
        number,
        name: None,
        open: true,
        template_overrides: templates,
        staged_template_overrides: None,
        charter_set: None,
        older_charter_sets: Box::new([]),
    }
}

#[test]
fn a_projects_template_override_changes_its_goal_shape_and_no_other_projects() {
    let config = jig_test_profile::config(1);
    let defaults = &config.core.defaults;
    let mut settings = WorkSettings::new(defaults);
    let mut facts = Facts::rules_only(1, defaults.rules.clone());
    facts.current.templates = defaults.templates.clone();
    let span = Duration::from_secs(60);
    let goal = TemplateOverride {
        template: GOAL,
        executor: None,
        budget: None,
        deadline: Some(TemplateDeadline::Span(span)),
        priority: Some(3),
    };
    facts.projects = Box::new([project(1, Box::new([goal])), project(2, Box::default())]);
    settings.revision(&facts);
    let shape = |project| goal_shape(&settings.project_templates(project));
    assert_eq!(shape(1), (TemplateDeadline::Span(span), Some(3)), "the project's override");
    assert_eq!(shape(2), goal_shape(&defaults.templates), "another project keeps the deployment's");
    assert_ne!(shape(2), shape(1));
}
