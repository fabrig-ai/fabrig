//! The project's agents, once per charter (temper/docs/design/domain/forge/change/branch-path.md).
use super::super::super::forge_route::{ASKING_TEMPLATE, DRAFTING_TEMPLATE, STATUS_CHARTER};
use crate::{Domain, ways};
use jig_domain_core::reads::ProjectFacts;
use jig_domain_core_vocabulary::people::Kind;
use jig_domain_core_vocabulary::people::TemplateExecutor;
use skein_lib::List;
use temper_engine_domain_forge::settings;
use temper_engine_domain_translate::project_ways;

pub(super) fn draw(domain: &Domain, project: u32, facts: &ProjectFacts, kind: Kind) -> ways::View {
    let inputs = super::super::inputs(domain, project, facts, kind, &[], None, None);
    let path = ways::derive(&inputs);
    let coordinator = match inputs.start {
        ways::Start::Chat | ways::Start::Way(_) => None,
        ways::Start::Goal { charter, .. } => Some(charter),
    };
    let mut review = false;
    for stop in &path.stops {
        review |= stop.step == ways::Step::Review;
    }
    let mut roles = List::<(u32, ways::Card)>::with_capacity(domain.limits.tasks.charters);
    for (number, when, name) in [
        (template(facts, 1), b"For each chat".as_slice(), b"Chat".as_slice()),
        (template(facts, ASKING_TEMPLATE), b"When you ask", b"Ask temper"),
        (template(facts, DRAFTING_TEMPLATE), b"When you start a draft", b"Drafter"),
        (coordinator, b"For each goal", b"Coordinator"),
        (Some(inputs.producer), b"For each change", b"Coding agent"),
        (if review { Some(inputs.reviewer) } else { None }, b"For each change", b"Reviewer"),
        (Some(STATUS_CHARTER), b"When you look at Home after landings or findings", b"Status agent"),
    ] {
        let Some(number) = number else { continue };
        push(domain, facts, &mut roles, number, when, name);
    }
    for charter in &facts.charters {
        if domain.forge.standing_task(project, charter.number).is_some() {
            push(domain, facts, &mut roles, charter.number, b"For each standing role", b"Standing role");
        }
    }
    for (_, follow) in domain.forge.follows(project).as_ref() {
        let Some(producer) = &follow.producer else { continue };
        let Some(Some(number)) = settings::producer_charter(producer) else { continue };
        push(domain, facts, &mut roles, number, b"For each follow change", b"Follow's coding agent");
    }
    ways::View::Roles(roles.into_boxed())
}

fn push(
    domain: &Domain,
    facts: &ProjectFacts,
    roles: &mut List<(u32, ways::Card)>,
    number: u32,
    when: &[u8],
    name: &[u8],
) {
    for (charter, _) in &*roles {
        if *charter == number {
            return;
        }
    }
    if let Some(agent) = project_ways::agent(facts, number) {
        let does = domain.forge.charter_words(number).unwrap_or(&agent.asked);
        let who = ways::role_who(when, does);
        roles.push((number, ways::role_card(&agent, &who, name))).expect("one role per configured charter");
    }
}

fn template(facts: &ProjectFacts, number: u32) -> Option<u32> {
    for template in &facts.templates {
        if template.number == number {
            return match template.executor {
                TemplateExecutor::Charter(charter) => Some(charter),
                TemplateExecutor::Chosen => None,
            };
        }
    }
    None
}
