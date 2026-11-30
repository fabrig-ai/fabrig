//! Route ways reads and mark their documents when the inputs change
//! (temper/docs/design/domain/forge/change/branch-path.md, 1).
use crate::{Domain, ways};
use jig_domain_contract::{Up, requests};
use skein_lib::{List, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::project_ways;

pub(crate) mod view;

pub(crate) fn inputs(
    domain: &Domain,
    project: u32,
    party: u64,
    items: &[ways::Item],
    repository: Option<&forge::Repository>,
    branch: Option<&[u8]>,
) -> ways::Inputs {
    project_ways::inputs(
        domain.engine.core(),
        &domain.forge,
        domain.config.forge_connector,
        project,
        party,
        items,
        repository,
        branch,
    )
}

pub(crate) fn document(domain: &Domain, project: u32, party: u64) -> ways::WaysDocument {
    project_ways::document(
        domain.engine.core(),
        &domain.forge,
        domain.config.forge_connector,
        project,
        party,
        &domain.config.ways_stock,
    )
}

pub(crate) fn mark(domain: &mut Domain, project: u32) {
    let mut subjects = List::with_capacity(1);
    subjects.push(Token::new(ways::subject(project))).expect("one project's ways");
    crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
}

/// The root sees the saved revision and role set in their committing decision.
pub(crate) fn saved(domain: &mut Domain, record: &jig_domain_core::Record) {
    use jig_domain_core::{CoreRecord, Record};
    match record {
        Record::Core(CoreRecord::Settings(jig_domain_core::settings::Record::Revision { history: false, .. })) => {
            mark_all(domain);
        }
        Record::People(
            jig_domain_people::Stored::Roles { project, .. } | jig_domain_people::Stored::Policy { project, .. },
        ) => mark(domain, *project),
        Record::Tasks(jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task))
            if task.label == 3 =>
        {
            mark(domain, task.project);
        }
        Record::Core(_) | Record::People(_) | Record::Tasks(_) | Record::Notes(_) | Record::Accounts(_) => {}
    }
}

pub(crate) fn mark_all(domain: &mut Domain) {
    let projects = domain.engine.core().projects.clone();
    for &project in &projects {
        mark(domain, project);
    }
}

pub(crate) fn erased(domain: &mut Domain, key: &forge::Key) {
    match key {
        forge::Key::Repository(_) => mark_all(domain),
        forge::Key::Call(_)
        | forge::Key::ProposedEffect(_)
        | forge::Key::Hold(_)
        | forge::Key::LimitHold(_)
        | forge::Key::Copy(_)
        | forge::Key::Names(_)
        | forge::Key::Subscription { .. }
        | forge::Key::BranchHead(_)
        | forge::Key::Writes(_)
        | forge::Key::PullState(_)
        | forge::Key::Ci { .. }
        | forge::Key::Landed(_)
        | forge::Key::Entry(_)
        | forge::Key::Client(_)
        | forge::Key::Closer(_)
        | forge::Key::Change(_)
        | forge::Key::Issue(_)
        | forge::Key::Release(_)
        | forge::Key::Application(_)
        | forge::Key::Writer(_)
        | forge::Key::Binding(_)
        | forge::Key::Setting(_)
        | forge::Key::Flight { .. }
        | forge::Key::Landing(_)
        | forge::Key::Receipt(_)
        | forge::Key::Forge(_)
        | forge::Key::PersonLink { .. }
        | forge::Key::ForgeNumber
        | forge::Key::Playground
        | forge::Key::Tier { .. }
        | forge::Key::Verification { .. }
        | forge::Key::Milestone(_)
        | forge::Key::LandingLog { .. }
        | forge::Key::Dismissed { .. }
        | forge::Key::Making(_)
        | forge::Key::PersonBrief { .. }
        | forge::Key::ProjectFacts { .. }
        | forge::Key::DotTemperRevision { .. }
        | forge::Key::RepositoryRevision { .. }
        | forge::Key::KeptDocuments { .. }
        | forge::Key::Documents { .. }
        | forge::Key::PendingDocumentsChange { .. }
        | forge::Key::PendingOfferDocuments { .. }
        | forge::Key::Looked { .. }
        | forge::Key::Device { .. }
        | forge::Key::LandedDraft { .. }
        | forge::Key::Away { .. }
        | forge::Key::Finding { .. }
        | forge::Key::Escalation { .. }
        | forge::Key::Follow { .. }
        | forge::Key::Red { .. }
        | forge::Key::RedPass { .. }
        | forge::Key::RedNumber
        | forge::Key::ChangeCold(_)
        | forge::Key::ChangeHot(_)
        | forge::Key::HistoryProject { .. }
        | forge::Key::HistoryEvent { .. }
        | forge::Key::HistoryChange { .. }
        | forge::Key::HistoryLanding { .. }
        | forge::Key::HistoryLast { .. }
        | forge::Key::Decided { .. } => {}
    }
}

#[cfg(test)]
pub(crate) mod tests;
